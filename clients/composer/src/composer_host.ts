// The page's side of a framed editor: what a web page loads to drive the editor in an `<iframe>`
// (`embedding.ts` is the editor's side, `docs/composer-security.md` the rules for the frame).
//
// Built into `dist/composer-host.js` with its types in `dist/composer-host.d.ts`, beside the
// editor it drives, so a page takes the pair from one commit of this repository.
//
//     const editor = await ComposerFrame.connect(iframe, { onHostMessage: (json) => core.parse(json) });
//     await editor.call("setComposerLabels", labels);
//     const document = await editor.call("composerDocument");
//
// The commands are the ones a native host calls on `window`, with the same arguments and results;
// a call resolves once the editor has run it. The editor's `composerHost` messages arrive at
// `onHostMessage` as the JSON a native host receives: hand them to the core's parser, unread, as a
// native host does, and give the answer it builds to `answerComposerRequest`.

import {
  EMBED_VERSION,
  type EditorCommand,
  type EditorCommands,
  type EmbedCall,
  embedSignal,
  isEmbedSignal,
} from "./wire";

export * from "./wire";
export type * from "./types";

export interface ComposerFrameOptions {
  /// Every `composerHost` message from the editor, as JSON, in the order sent.
  onHostMessage?: (message: string) => void;
  /// The frame loaded the editor again and is connected afresh, holding nothing: seed it again.
  /// Calls in flight when it went are refused.
  onReconnect?: () => void;
  /// The connection failed after it was made: the frame loaded an editor of another version. Every
  /// call from then on is refused with the same error.
  onError?: (error: ComposerFrameError) => void;
  /// How long `connect` waits for the editor, in milliseconds. Default ten seconds.
  timeoutMs?: number;
  /// Gives up connecting, and closes the connection once made: for a view that goes before the
  /// editor answers. One connection per frame at a time: two would take the port from each other.
  signal?: AbortSignal;
}

/// Why a call or a connection failed: the editor refused it, went, or never answered.
export class ComposerFrameError extends Error {
  override name = "ComposerFrameError";
}

type Result<C extends EditorCommand> = ReturnType<EditorCommands[C]>;

interface Pending {
  resolve(value: unknown): void;
  reject(error: ComposerFrameError): void;
}

export class ComposerFrame {
  private port: MessagePort | null = null;
  /// The editor document the port belongs to (`EmbedSignal.load`).
  private load: string | undefined;
  private readonly pending = new Map<number, Pending>();
  private nextId = 1;
  private closed = false;
  private readonly listener = (event: MessageEvent) => this.signalled(event);

  private constructor(
    private readonly page: Window,
    private readonly editor: Window,
    private readonly options: ComposerFrameOptions,
    private connected: ((error: ComposerFrameError | null) => void) | null,
  ) {}

  /// Connects to the editor in `frame`, whether it has loaded yet or not, and resolves once it
  /// answers. Refused when the frame is not sandboxed as Layer 4 requires (`allow-scripts` and no
  /// `allow-same-origin`), or holds no editor of this protocol's version in time. A frame may be
  /// connected again once the page has closed an earlier connection to it.
  static connect(frame: HTMLIFrameElement, options: ComposerFrameOptions = {}): Promise<ComposerFrame> {
    const page = frame.ownerDocument.defaultView;
    const editor = frame.contentWindow;
    if (!page || !editor) {
      return Promise.reject(new ComposerFrameError("the frame is not in a document"));
    }
    // With both, the editor would share the page's origin, and the sandbox would hold nothing.
    if (!frame.sandbox.contains("allow-scripts") || frame.sandbox.contains("allow-same-origin")) {
      return Promise.reject(new ComposerFrameError("the frame must be sandboxed with allow-scripts alone"));
    }
    return new Promise((resolve, reject) => {
      const timer = page.setTimeout(
        () => host.fail(new ComposerFrameError("the editor did not answer")),
        options.timeoutMs ?? 10_000,
      );
      const host: ComposerFrame = new ComposerFrame(page, editor, options, (error) => {
        page.clearTimeout(timer);
        if (error) reject(error);
        else resolve(host);
      });
      if (options.signal?.aborted) {
        host.close();
        return;
      }
      options.signal?.addEventListener("abort", () => host.close(), { once: true });
      page.addEventListener("message", host.listener);
      // An editor that loaded before this listener did has said `ready` already: ask again.
      editor.postMessage(embedSignal("probe"), "*");
    });
  }

  /// Runs one command in the editor and resolves with its result.
  call<C extends EditorCommand>(command: C, ...args: Parameters<EditorCommands[C]>): Promise<Result<C>> {
    const port = this.port;
    if (!port || this.closed) {
      return Promise.reject(new ComposerFrameError("the editor is not connected"));
    }
    const id = this.nextId++;
    return new Promise<Result<C>>((resolve, reject) => {
      this.pending.set(id, { resolve: resolve as (value: unknown) => void, reject });
      try {
        port.postMessage({ id, call: command, args } satisfies EmbedCall);
      } catch (error) {
        // Arguments a structured clone cannot carry: a function, a DOM node.
        this.pending.delete(id);
        reject(new ComposerFrameError(`${command} could not be sent: ${String(error)}`));
      }
    });
  }

  /// Stops talking to the editor. Calls in flight are refused; the frame itself is the page's, and
  /// should be closed with it: a page that drops the frame without closing leaves calls in flight
  /// unanswered.
  close(): void {
    this.fail(new ComposerFrameError("the editor was closed"));
  }

  private fail(error: ComposerFrameError): void {
    this.closed = true;
    this.page.removeEventListener("message", this.listener);
    this.detach(error);
    this.connected?.(error);
    this.connected = null;
  }

  /// Drops the port and refuses every call waiting on it.
  private detach(error: ComposerFrameError): void {
    if (this.port) {
      this.port.onmessage = null;
      this.port.close();
      this.port = null;
    }
    for (const pending of this.pending.values()) pending.reject(error);
    this.pending.clear();
  }

  /// A handshake message on the page's window. Only the frame's own editor is heard.
  private signalled(event: MessageEvent): void {
    if (this.closed || event.source !== this.editor) return;
    const data: unknown = event.data;
    if (!isEmbedSignal(data, "ready")) return;
    if (data.version !== EMBED_VERSION) {
      const error = new ComposerFrameError(`the editor speaks version ${data.version}, not ${EMBED_VERSION}`);
      const wasConnected = this.port !== null;
      this.fail(error);
      if (wasConnected) this.options.onError?.(error);
      return;
    }
    // The same document's `ready` again: an answer to the probe that crossed its first one.
    if (this.port && data.load === this.load) return;
    const reloaded = this.port !== null;
    if (reloaded) this.detach(new ComposerFrameError("the editor was loaded again"));
    this.load = data.load;
    const channel = new MessageChannel();
    this.port = channel.port1;
    channel.port1.onmessage = (message: MessageEvent) => this.received(message.data);
    // `*`: the frame's origin is opaque, so it has no name to target; `event.source` named it.
    this.editor.postMessage(embedSignal("connect", data.load), "*", [channel.port2]);
    if (reloaded) this.options.onReconnect?.();
    this.connected?.(null);
    this.connected = null;
  }

  /// A message on the port: a call's reply, or a `composerHost` message.
  private received(data: unknown): void {
    const message = data as { reply?: unknown; value?: unknown; error?: unknown; host?: unknown } | null;
    if (typeof message?.host === "string") {
      this.options.onHostMessage?.(message.host);
      return;
    }
    if (typeof message?.reply !== "number") return;
    const pending = this.pending.get(message.reply);
    if (!pending) return;
    this.pending.delete(message.reply);
    if (typeof message.error === "string") pending.reject(new ComposerFrameError(message.error));
    else pending.resolve(message.value);
  }
}
