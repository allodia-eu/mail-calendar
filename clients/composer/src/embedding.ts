// How a web page reaches the editor it frames (`docs/composer-security.md`, "Framed by a web page").
//
// The page loads the editor into a sandboxed `<iframe>`, which gives it an origin of its own: the
// page cannot run script in it and it cannot reach into the page. The two talk over one
// `MessagePort` the page hands over in a handshake, so no other window ever hears a word. The
// handshake travels as window messages and carries no content: the editor says `ready` to its
// parent once its commands are installed, and again whenever the page asks (`probe`, for a page
// that attached after the frame loaded or connects again); the page answers `connect`, with the
// port and the name of the document it answers (`load`), so a `connect` meant for a document this
// frame held before is refused. A later `connect` from the parent replaces the port: a page that
// closed its side, or mounted again, connects afresh. Anything from any other window is ignored.
//
// The editor accepts any parent: who may frame it is the server's to say, by the `frame-ancestors`
// of the response that serves it (`docs/composer-security.md`, Layer 4).
//
// On the port the page calls the commands a native host calls on `window` (`EmbedCall`), and each
// is answered with its result or why it failed (`EmbedReply`). The editor's `composerHost`
// messages travel back as the same JSON a native host receives (`EmbedHostMessage`).

import type { Post } from "./bindings";
import {
  EMBED_VERSION,
  type EditorCommands,
  type EmbedCall,
  type EmbedHostMessage,
  type EmbedReply,
  embedSignal,
  isEmbedSignal,
} from "./wire";

export interface Embedding {
  /// The way to the page once it has connected, or `null`: before then, and in a native host.
  channel(): Post | null;
}

/// Listens for a parent page's port when `win` is framed. Does nothing in a window of its own,
/// which is how every native host shows the editor.
export function installEmbedding(win: Window, commands: EditorCommands): Embedding {
  const parent = win.parent;
  if (!parent || parent === win) return { channel: () => null };
  let port: MessagePort | null = null;
  const ready = embedSignal("ready", loadId(win));
  const post: Post = (message) => port?.postMessage({ host: message } satisfies EmbedHostMessage);
  win.addEventListener("message", (event) => {
    if (event.source !== parent) return;
    if (isEmbedSignal(event.data, "probe")) {
      parent.postMessage(ready, "*");
      return;
    }
    const [given] = event.ports;
    const data: unknown = event.data;
    if (!isEmbedSignal(data, "connect") || data.version !== EMBED_VERSION || data.load !== ready.load) return;
    if (!given) return;
    port?.close();
    port = given;
    given.onmessage = (message: MessageEvent) => {
      const reply = run(commands, message.data);
      if (reply) given.postMessage(reply);
    };
  });
  // `*`: a sandboxed frame cannot name its parent's origin, and this message says nothing but that
  // the editor is listening.
  parent.postMessage(ready, "*");
  return { channel: () => (port ? post : null) };
}

/// A name for this document, unlike any earlier one in the same frame. Not a secret.
function loadId(win: Window): string {
  const bytes = win.crypto.getRandomValues(new Uint8Array(8));
  return Array.from(bytes, (byte) => byte.toString(16).padStart(2, "0")).join("");
}

/// Runs one call from the page. Anything that is not a call is dropped unanswered, since it has no
/// id to answer; a call of no command is answered with an error.
export function run(commands: EditorCommands, data: unknown): EmbedReply | null {
  const call = data as Partial<EmbedCall> | null;
  if (!call || typeof call !== "object" || typeof call.id !== "number" || !Array.isArray(call.args)) {
    return null;
  }
  const name = call.call;
  if (typeof name !== "string" || !Object.hasOwn(commands, name)) {
    return { reply: call.id, error: `no command ${String(name)}` };
  }
  try {
    const command = commands[name] as (...args: unknown[]) => unknown;
    const value = command(...call.args);
    return { reply: call.id, value: value ?? null };
  } catch (error) {
    return { reply: call.id, error: error instanceof Error ? error.message : String(error) };
  }
}
