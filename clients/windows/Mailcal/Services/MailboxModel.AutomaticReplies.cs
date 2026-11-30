// Settings → Automatic replies as the core draws it (docs/automatic-replies.md): the page and the
// intents it sends. Nothing is cached here: the page is read from the core's memory when it is
// drawn, and every intent returns at once.

using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Services;

public sealed partial class MailboxModel
{
    /// <summary>Raised when Settings → Automatic replies may have changed
    /// (<c>Surface.AutomaticReplies</c>, and <c>Surface.Settings</c>).</summary>
    internal event Action? AutomaticRepliesChanged;

    /// <summary>The page, or <c>null</c> before the app has connected.</summary>
    internal AutomaticRepliesPage? AutomaticRepliesPage() => _app?.AutomaticRepliesPage();

    /// <summary>A change on the page. Returns at once.</summary>
    internal void ChangeAutomaticReplies(AutomaticRepliesIntent intent) =>
        _app?.Dispatch(new Intent.AutomaticReplies(intent));

    /// <summary>One change to the form, sent as it is made.</summary>
    internal void ChangeAutomaticReply(AutomaticReplyChange change) =>
        ChangeAutomaticReplies(new AutomaticRepliesIntent.Change(change));

    /// <summary>The page came on screen: every account's reply is read again, in the background.</summary>
    internal void AutomaticRepliesPageOpened() => _app?.AutomaticRepliesPageOpened();

    private void RaiseAutomaticRepliesChanged() => AutomaticRepliesChanged?.Invoke();
}
