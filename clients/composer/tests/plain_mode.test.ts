import { describe, expect, test } from "bun:test";

import { composerPlainText, installPlainMode, plainChord, plainPaste } from "../src/plain_mode";
import { setPlainText } from "../src/seeds";
import { harness } from "./support";

function key(init: Partial<KeyboardEvent>): KeyboardEvent & { prevented: boolean } {
  const event = {
    key: "",
    code: "",
    ctrlKey: false,
    metaKey: false,
    altKey: false,
    shiftKey: false,
    prevented: false,
    preventDefault() {
      this.prevented = true;
    },
    ...init,
  };
  return event as unknown as KeyboardEvent & { prevented: boolean };
}

describe("the body's text", () => {
  test("a text loaded with a blank line comes back as it went in", () => {
    const { editor } = harness("");
    for (const text of ["a\n\nb", "a\n\n\nb", "one", "", "a\n", "\nb", "  indented\tand tabbed"]) {
      setPlainText(editor, text);
      expect(composerPlainText(editor)).toBe(text);
    }
  });

  test("reads the lines an engine makes as the person types", () => {
    const { editor } = harness("first<div>second</div><div><br></div><div>fourth<br>fifth</div>");
    expect(composerPlainText(editor)).toBe("first\nsecond\n\nfourth\nfifth");
  });

  test("reads a nested block and a no-break space as one line each", () => {
    const { editor } = harness("<div><div>a&nbsp;&nbsp;b</div></div><p>c</p>");
    expect(composerPlainText(editor)).toBe("a  b\nc");
  });
});

describe("a plain-text field", () => {
  test("hides the toolbar, and shows it again when switched off", () => {
    const { editor } = harness("");
    const doc = editor.ownerDocument;
    const toolbar = doc.createElement("div") as unknown as HTMLElement;
    const mode = installPlainMode(editor, toolbar);
    expect(mode.on()).toBe(false);
    expect(toolbar.hidden).toBe(false);

    mode.set(true);
    expect(mode.on()).toBe(true);
    expect(toolbar.hidden).toBe(true);
    expect(doc.body.classList.contains("plain-text")).toBe(true);

    mode.set(false);
    expect(toolbar.hidden).toBe(false);
    expect(doc.body.classList.contains("plain-text")).toBe(false);
  });

  test("cancels the engine's own formatting, and only while on", () => {
    const { editor } = harness("");
    const toolbar = editor.ownerDocument.createElement("div") as unknown as HTMLElement;
    const mode = installPlainMode(editor, toolbar);
    const input = (inputType: string) => {
      const event = new editor.ownerDocument.defaultView!.Event("beforeinput", { cancelable: true });
      Object.assign(event, { inputType });
      editor.dispatchEvent(event);
      return event.defaultPrevented;
    };
    expect(input("formatBold")).toBe(false);
    mode.set(true);
    for (const type of ["formatBold", "formatItalic", "insertUnorderedList", "insertOrderedList"]) {
      expect(input(type)).toBe(true);
    }
    expect(input("insertText")).toBe(false);
    expect(input("insertParagraph")).toBe(false);
  });

  test("formatting chords do nothing", () => {
    for (const letter of ["b", "i", "u", "k", "B"]) {
      for (const mod of [{ ctrlKey: true }, { metaKey: true }]) {
        const event = key({ key: letter, ...mod });
        expect(plainChord(event, false)).toBe("none");
        expect(event.prevented).toBe(true);
      }
    }
  });

  test("keeps undo and redo, a literal tab, and leaves other keys alone", () => {
    expect(plainChord(key({ key: "z", ctrlKey: true }), false)).toBe("undo");
    expect(plainChord(key({ key: "z", ctrlKey: true, shiftKey: true }), false)).toBe("redo");
    const tab = key({ key: "Tab" });
    expect(plainChord(tab, false)).toBe("tab");
    expect(tab.prevented).toBe(true);
    expect(plainChord(key({ key: "Tab", shiftKey: true }), false)).toBe("none");
    for (const typed of [" ", "-", "a", "Enter"]) {
      const event = key({ key: typed });
      expect(plainChord(event, false)).toBeNull();
      expect(event.prevented).toBe(false);
    }
  });

  test("a paste inserts the clipboard's text and nothing else", () => {
    let prevented = false;
    const inserted: string[] = [];
    const event = {
      preventDefault: () => (prevented = true),
      clipboardData: {
        getData: (type: string) => (type === "text/plain" ? "plain" : "<b>bold</b>"),
        files: [{ type: "image/png" }],
        items: [],
      },
    } as unknown as ClipboardEvent;
    plainPaste(event, (text) => inserted.push(text));
    expect(prevented).toBe(true);
    expect(inserted).toEqual(["plain"]);
  });

  test("a paste with no text inserts nothing visible", () => {
    const inserted: string[] = [];
    plainPaste({ preventDefault() {}, clipboardData: null } as unknown as ClipboardEvent, (t) =>
      inserted.push(t),
    );
    expect(inserted).toEqual([""]);
  });
});
