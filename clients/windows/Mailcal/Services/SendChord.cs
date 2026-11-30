// Which key chord sends from the composer (docs/sending.md rule 7). Plain BCL, so Mailcal.Tests
// pins it. `Read` states the rule; two places apply it and must agree with it: the composer's XAML
// `KeyboardAccelerator` (Ctrl+Enter) for the native fields, and `EditorScript` in the editor's
// WebView2, which never hands a key to the XAML tree and so posts the chord out itself.

namespace Allodia.Mailcal.Services;

/// <summary>The send chord, by virtual key.</summary>
internal static class SendChord
{
    private const int KeyEnter = 0x0D;

    /// <summary>The message the editor posts when the chord is pressed in its body.</summary>
    internal const string EditorMessage = "mailcal:send-chord";

    /// <summary>Ctrl+Enter sends; Shift, and Alt (Ctrl+Alt is AltGr on many layouts), make it another chord.</summary>
    internal static bool Read(int virtualKey, bool ctrl, bool shift, bool alt) =>
        virtualKey == KeyEnter && ctrl && !shift && !alt;

    /// <summary>
    /// The script that makes the editor post <see cref="EditorMessage"/> on the chord. It listens
    /// in the capture phase and swallows the key, so the editor never also inserts a line, and
    /// lets an IME composition commit with its own Enter.
    /// </summary>
    internal static string EditorScript =>
        "window.addEventListener('keydown',function(e){" +
        "if(e.isComposing||e.key!=='Enter'||!e.ctrlKey||e.shiftKey||e.altKey||e.metaKey){return;}" +
        "e.preventDefault();e.stopPropagation();" +
        "window.chrome.webview.postMessage('" + EditorMessage + "');},true);";
}
