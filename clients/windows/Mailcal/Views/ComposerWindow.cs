// A draft in a window of its own (docs/reading-window.md), raised by replying or forwarding from
// inside a reading window, or popped out of the reading pane.
//
// It hosts ComposerView, the same composer the shell renders in the reading pane's column, built
// from the same ComposeContext: so a reply raised in a window is seeded, signed, submitted and
// discarded by the paths that already existed. What this file adds is the window around it.
//
// THE MAIN WINDOW'S COMPOSER DOES NOT MOVE ON ITS OWN. A reply raised in the reading pane still
// replaces that pane, which is a shipped capability; it comes here only when the person pops it out.

using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Windows.Graphics;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>One detached composer window: a full composer over one draft.</summary>
internal sealed class ComposerWindow : ReusableWindow
{
    // This open's: the window is kept and shown again for another draft (ReusableWindow).
    private ComposerView? _view;

    /// <summary>Roomy enough for the recipient fields and the editor without a scroll.</summary>
    private const int DefaultWidth = 780;
    private const int DefaultHeight = 680;

    /// <summary>Shows <paramref name="request"/> in this window.</summary>
    internal void Open(MailboxModel model, ComposeContext request)
    {
        var view = new ComposerView();
        _view = view;
        // Named after the DRAFT, so two open drafts are distinguishable in the window list the OS
        // draws. The subject the composer opens with, falling back to what it is doing when there
        // is none: a forward of an unsubjected message would otherwise be a window called nothing.
        Fill(
            view,
            string.IsNullOrWhiteSpace(request.InitialSubject) ? request.Title : request.InitialSubject,
            new SizeInt32(DefaultWidth, DefaultHeight));
        AppearanceApplied(App.Shell?.Painted.Current ?? model.CurrentAppearance);

        // Send and Discard both finish the draft, and both close the window: the composer has no
        // pane to give back here.
        view.Init(model, request, Park);
    }

    /// <summary>Repaints this window when the app's appearance changes under it.</summary>
    internal void AppearanceApplied(Appearance appearance)
    {
        if (Content is FrameworkElement root)
        {
            root.RequestedTheme = MainWindow.Theme(appearance);
        }
    }

    // CLOSING THE WINDOW IS LEAVING THE COMPOSER: what was written in it is kept in Drafts and
    // nobody is asked (docs/drafts.md, "Leaving a composer"). The close is held while the composer
    // reads its document, which needs the editor's WebView alive, and then let go. Raised only for
    // a close through the window's own chrome or the system, never for Send and Discard, which have
    // already finished the composition.
    protected override Task LeaveAsync() => _view?.LeaveAsync() ?? Task.CompletedTask;

    protected override void OnParked()
    {
        App.Shell?.ForgetComposerWindow(this);
        if (_view is { } view)
        {
            view.Teardown();
            ReleaseProbe.Watch(view, "composer window");
        }
        _view = null;
    }
}
