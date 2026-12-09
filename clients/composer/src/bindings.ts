// How a native host reaches the editor: each command as a function on the editor's `window`, which
// the host runs as script, and the `composerHost` channel its WebView offers for the way back.

import type { EditorCommands } from "./wire";

/// Sends one `composerHost` message to the host.
export type Post = (message: string) => void;

/// Installs every command as a `window` function of the same name, the seams native hosts call.
export function installWindowSeams(win: Window, commands: EditorCommands): void {
  Object.assign(win, commands);
}

/// The channel this WebView offers, or `null` when it offers none.
export function nativeChannel(win: Window): Post | null {
  const scope = win as unknown as {
    webkit?: { messageHandlers?: { composerHost?: { postMessage(message: string): void } } };
    chrome?: { webview?: { postMessage(message: string): void } };
    composerHost?: { postMessage(message: string): void };
  };
  // A `WKScriptMessageHandler` (Apple) or a script-message handler (WebKitGTK).
  const handler = scope.webkit?.messageHandlers?.composerHost;
  if (handler) return (message) => handler.postMessage(message);
  // WebView2's web message, present only when the host enabled it.
  const webview = scope.chrome?.webview;
  if (webview) return (message) => webview.postMessage(message);
  // Android's injected object.
  const injected = scope.composerHost;
  if (injected) return (message) => injected.postMessage(message);
  return null;
}
