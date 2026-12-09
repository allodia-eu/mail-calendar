// GENERATED FILE; do not edit. Built from clients/composer/src/composer_host.ts by
// "cd clients/composer && bun run build", and checked by "bun run check" like editor.html.
// src/wire.ts
var HOST_CHANNEL_KINDS = [
  "link",
  "history",
  "caret",
  "scroll",
  "reply_draft",
  "colours",
  "background"
];
var EMBED_PROTOCOL = "allodia-composer";
var EMBED_VERSION = 1;
function isEmbedSignal(value, type) {
  const signal = value;
  return typeof signal === "object" && signal !== null && signal.protocol === EMBED_PROTOCOL && typeof signal.version === "number" && signal.type === type;
}
function embedSignal(type, load) {
  return load === undefined ? { protocol: EMBED_PROTOCOL, version: EMBED_VERSION, type } : { protocol: EMBED_PROTOCOL, version: EMBED_VERSION, type, load };
}

// src/composer_host.ts
class ComposerFrameError extends Error {
  name = "ComposerFrameError";
}

class ComposerFrame {
  page;
  editor;
  options;
  connected;
  port = null;
  load;
  pending = new Map;
  nextId = 1;
  closed = false;
  listener = (event) => this.signalled(event);
  constructor(page, editor, options, connected) {
    this.page = page;
    this.editor = editor;
    this.options = options;
    this.connected = connected;
  }
  static connect(frame, options = {}) {
    const page = frame.ownerDocument.defaultView;
    const editor = frame.contentWindow;
    if (!page || !editor) {
      return Promise.reject(new ComposerFrameError("the frame is not in a document"));
    }
    if (!frame.sandbox.contains("allow-scripts") || frame.sandbox.contains("allow-same-origin")) {
      return Promise.reject(new ComposerFrameError("the frame must be sandboxed with allow-scripts alone"));
    }
    return new Promise((resolve, reject) => {
      const timer = page.setTimeout(() => host.fail(new ComposerFrameError("the editor did not answer")), options.timeoutMs ?? 1e4);
      const host = new ComposerFrame(page, editor, options, (error) => {
        page.clearTimeout(timer);
        if (error)
          reject(error);
        else
          resolve(host);
      });
      if (options.signal?.aborted) {
        host.close();
        return;
      }
      options.signal?.addEventListener("abort", () => host.close(), { once: true });
      page.addEventListener("message", host.listener);
      editor.postMessage(embedSignal("probe"), "*");
    });
  }
  call(command, ...args) {
    const port = this.port;
    if (!port || this.closed) {
      return Promise.reject(new ComposerFrameError("the editor is not connected"));
    }
    const id = this.nextId++;
    return new Promise((resolve, reject) => {
      this.pending.set(id, { resolve, reject });
      try {
        port.postMessage({ id, call: command, args });
      } catch (error) {
        this.pending.delete(id);
        reject(new ComposerFrameError(`${command} could not be sent: ${String(error)}`));
      }
    });
  }
  close() {
    this.fail(new ComposerFrameError("the editor was closed"));
  }
  fail(error) {
    this.closed = true;
    this.page.removeEventListener("message", this.listener);
    this.detach(error);
    this.connected?.(error);
    this.connected = null;
  }
  detach(error) {
    if (this.port) {
      this.port.onmessage = null;
      this.port.close();
      this.port = null;
    }
    for (const pending of this.pending.values())
      pending.reject(error);
    this.pending.clear();
  }
  signalled(event) {
    if (this.closed || event.source !== this.editor)
      return;
    const data = event.data;
    if (!isEmbedSignal(data, "ready"))
      return;
    if (data.version !== EMBED_VERSION) {
      const error = new ComposerFrameError(`the editor speaks version ${data.version}, not ${EMBED_VERSION}`);
      const wasConnected = this.port !== null;
      this.fail(error);
      if (wasConnected)
        this.options.onError?.(error);
      return;
    }
    if (this.port && data.load === this.load)
      return;
    const reloaded = this.port !== null;
    if (reloaded)
      this.detach(new ComposerFrameError("the editor was loaded again"));
    this.load = data.load;
    const channel = new MessageChannel;
    this.port = channel.port1;
    channel.port1.onmessage = (message) => this.received(message.data);
    this.editor.postMessage(embedSignal("connect", data.load), "*", [channel.port2]);
    if (reloaded)
      this.options.onReconnect?.();
    this.connected?.(null);
    this.connected = null;
  }
  received(data) {
    const message = data;
    if (typeof message?.host === "string") {
      this.options.onHostMessage?.(message.host);
      return;
    }
    if (typeof message?.reply !== "number")
      return;
    const pending = this.pending.get(message.reply);
    if (!pending)
      return;
    this.pending.delete(message.reply);
    if (typeof message.error === "string")
      pending.reject(new ComposerFrameError(message.error));
    else
      pending.resolve(message.value);
  }
}
export {
  ComposerFrame,
  ComposerFrameError,
  EMBED_PROTOCOL,
  EMBED_VERSION,
  HOST_CHANNEL_KINDS,
  embedSignal,
  isEmbedSignal
};
