// A web page and the editor it frames, each over its own end of the handshake: the editor's
// `installEmbedding` and the page's `ComposerFrame`, on stand-in windows and real message ports.

import { describe, expect, test } from "bun:test";

import { ComposerFrame, ComposerFrameError } from "../src/composer_host";
import { installEmbedding, run } from "../src/embedding";
import { EMBED_PROTOCOL, type EditorCommands, embedSignal } from "../src/wire";

/// A window whose `postMessage` delivers, a task later, a message from `sender`.
class StandInWindow extends EventTarget {
  parent: StandInWindow = this;
  sender: StandInWindow | null = null;
  readonly posted: unknown[] = [];
  crypto = globalThis.crypto;
  setTimeout = globalThis.setTimeout.bind(globalThis);
  clearTimeout = globalThis.clearTimeout.bind(globalThis);

  postMessage(data: unknown, _origin: string, ports: MessagePort[] = []): void {
    this.posted.push(data);
    const event = Object.assign(new Event("message"), { data, source: this.sender, ports });
    setTimeout(() => this.dispatchEvent(event), 0);
  }
}

/// A page and the editor window it frames.
function pair() {
  const page = new StandInWindow();
  const editor = new StandInWindow();
  editor.parent = page;
  editor.sender = page;
  page.sender = editor;
  const frame = { ownerDocument: { defaultView: page }, contentWindow: editor };
  return { page, editor, frame: frame as unknown as HTMLIFrameElement };
}

/// Commands that record what they were given, and answer as the editor's do.
function commands() {
  const given: unknown[][] = [];
  const table = {
    setComposerLabels: (labels: unknown) => {
      given.push(["setComposerLabels", labels]);
    },
    composerRevision: () => 7,
    pasteComposerHtml: (html: unknown) => typeof html === "string" && html.length > 0,
    focusComposerBody: () => {
      throw new Error("no editor");
    },
  };
  return { given, table: table as unknown as EditorCommands };
}

const asWindow = (win: StandInWindow) => win as unknown as Window;
const tick = () => new Promise((resolve) => setTimeout(resolve, 5));

describe("a page framing the editor", () => {
  test("connects to an editor that was ready before the page listened", async () => {
    const { editor, frame } = pair();
    const { table } = commands();
    installEmbedding(asWindow(editor), table);
    await tick();
    const host = await ComposerFrame.connect(frame);
    expect(await host.call("composerRevision")).toBe(7);
  });

  test("connects to an editor that loads after the page listens", async () => {
    const { editor, frame } = pair();
    const { table } = commands();
    const connecting = ComposerFrame.connect(frame);
    installEmbedding(asWindow(editor), table);
    const host = await connecting;
    expect(await host.call("pasteComposerHtml", "<b>hi</b>")).toBe(true);
  });

  test("hands each command its arguments, and a command with no result answers null", async () => {
    const { editor, frame } = pair();
    const { table, given } = commands();
    installEmbedding(asWindow(editor), table);
    const host = await ComposerFrame.connect(frame);
    expect(await host.call("setComposerLabels", { bold: "Vet" })).toBeNull();
    expect(given).toEqual([["setComposerLabels", { bold: "Vet" }]]);
  });

  test("refuses a call whose command throws, and one the editor does not have", async () => {
    const { editor, frame } = pair();
    installEmbedding(asWindow(editor), commands().table);
    const host = await ComposerFrame.connect(frame);
    expect(host.call("focusComposerBody")).rejects.toThrow(new ComposerFrameError("no editor"));
    expect(host.call("composerDocument")).rejects.toThrow(ComposerFrameError);
  });

  test("hears the editor's host messages as the JSON a native host receives", async () => {
    const { editor, frame } = pair();
    const embedding = installEmbedding(asWindow(editor), commands().table);
    expect(embedding.channel()).toBeNull();
    const heard: string[] = [];
    await ComposerFrame.connect(frame, { onHostMessage: (message) => heard.push(message) });
    await tick();
    embedding.channel()?.('{"id":0,"request":{"history":{"undo":true,"redo":false}}}');
    await tick();
    expect(heard).toEqual(['{"id":0,"request":{"history":{"undo":true,"redo":false}}}']);
  });

  test("names both versions when the editor speaks another", async () => {
    const { page, editor, frame } = pair();
    const connecting = ComposerFrame.connect(frame);
    page.postMessage({ protocol: EMBED_PROTOCOL, version: 99, type: "ready" }, "*");
    expect(connecting).rejects.toThrow("the editor speaks version 99, not 1");
    await tick();
    expect(editor.posted).toEqual([embedSignal("probe")]);
  });

  test("gives up on a frame that holds no editor", async () => {
    const { frame } = pair();
    expect(ComposerFrame.connect(frame, { timeoutMs: 10 })).rejects.toThrow("the editor did not answer");
  });

  test("connects afresh to an editor loaded again, refusing what was in flight", async () => {
    const { page, editor, frame } = pair();
    // The first document keeps its port and never answers: it is gone before it could.
    const kept: MessagePort[] = [];
    editor.addEventListener("message", (event) => kept.push(...(event as MessageEvent).ports));
    let reconnected = 0;
    const connecting = ComposerFrame.connect(frame, { onReconnect: () => reconnected++ });
    page.postMessage(embedSignal("ready", "first"), "*");
    const host = await connecting;
    await tick();
    const inFlight = host.call("composerRevision");
    installEmbedding(asWindow(editor), commands().table);
    expect(inFlight).rejects.toThrow("the editor was loaded again");
    await tick();
    expect(reconnected).toBe(1);
    expect(await host.call("composerRevision")).toBe(7);
    for (const port of kept) port.close();
  });

  test("refuses every call once closed", async () => {
    const { editor, frame } = pair();
    installEmbedding(asWindow(editor), commands().table);
    const host = await ComposerFrame.connect(frame);
    host.close();
    expect(host.call("composerRevision")).rejects.toThrow("the editor is not connected");
  });
});

describe("the editor's side", () => {
  test("listens for no page in a window of its own, as every native host shows it", () => {
    const win = new StandInWindow();
    const embedding = installEmbedding(asWindow(win), commands().table);
    expect(win.posted).toEqual([]);
    expect(embedding.channel()).toBeNull();
  });

  test("keeps the first port its parent hands over, and hears no other window", async () => {
    const { page, editor } = pair();
    const embedding = installEmbedding(asWindow(editor), commands().table);
    const stranger = new StandInWindow();
    editor.sender = stranger;
    editor.postMessage(embedSignal("connect"), "*", [new MessageChannel().port2]);
    await tick();
    expect(embedding.channel()).toBeNull();

    editor.sender = page;
    const first = new MessageChannel();
    editor.postMessage(embedSignal("connect"), "*", [first.port2]);
    await tick();
    const second = new MessageChannel();
    editor.postMessage(embedSignal("connect"), "*", [second.port2]);
    await tick();
    const heard: unknown[] = [];
    first.port1.onmessage = (event) => heard.push(event.data);
    second.port1.onmessage = () => heard.push("second");
    embedding.channel()?.("{}");
    await tick();
    expect(heard).toEqual([{ host: "{}" }]);
    first.port1.close();
    second.port1.close();
  });

  test("answers a probe with ready until connected, and refuses a connect of another version", async () => {
    const { page, editor } = pair();
    const embedding = installEmbedding(asWindow(editor), commands().table);
    editor.postMessage(embedSignal("probe"), "*");
    await tick();
    expect(page.posted).toHaveLength(2);
    const [first, again] = page.posted as { type: string; load: string }[];
    expect(first?.type).toBe("ready");
    expect(again).toEqual(first as never);
    expect(first?.load).toMatch(/^[0-9a-f]{16}$/);
    editor.postMessage({ ...embedSignal("connect"), version: 2 }, "*", [new MessageChannel().port2]);
    await tick();
    expect(embedding.channel()).toBeNull();
  });

  test("drops what is not a call, and answers a call of no command with an error", () => {
    const { table } = commands();
    expect(run(table, null)).toBeNull();
    expect(run(table, { call: "composerRevision", args: [] })).toBeNull();
    expect(run(table, { id: 1, call: "composerRevision", args: "no" })).toBeNull();
    expect(run(table, { id: 2, call: "toString", args: [] })).toEqual({ reply: 2, error: "no command toString" });
    expect(run(table, { id: 3, call: "composerRevision", args: [] })).toEqual({ reply: 3, value: 7 });
  });
});
