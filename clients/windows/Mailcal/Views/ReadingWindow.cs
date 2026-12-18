// A message in a window of its own (docs/reading-window.md).
//
// Everything the window draws is ReadingView, the same view the reading pane draws, reading a slot
// of its own in the core. What this file adds is the three things only a window has: where its body
// comes from, what its action row does when there is no pane to fall back to, and telling the core
// to drop the body once the window has gone.
//
// A window is a VIEW OF THE RUNNING APP, never a second instance of it: it is handed the shell's
// one MailboxModel, so there is one core over one store however many windows are open.

using Allodia.Mailcal.Services;
using Allodia.Mailcal.ViewModels;
using Microsoft.UI.Xaml;
using Windows.Graphics;
using uniffi.mailcal_bindings;

namespace Allodia.Mailcal.Views;

/// <summary>One detached reading window: a full reading view over one message.</summary>
internal sealed class ReadingWindow : ReusableWindow
{
    // This open's: the window is kept and shown again for another message (ReusableWindow).
    private MailboxModel? _model;
    private WindowReader? _reader;
    private ReadingView? _view;

    /// <summary>The shell's own default, so a window opens wide enough for the whole action row
    /// rather than at whatever size the toolkit picks.</summary>
    private const int DefaultWidth = 760;
    private const int DefaultHeight = 620;

    /// <summary>Shows <paramref name="reader"/>'s slot in this window.</summary>
    /// <remarks>
    /// The window is built around the reader the model already minted, never around a fresh open:
    /// the fetch, the bounded retry, the loading threshold and the mark-read all belong to the one
    /// open the model dispatched, so there is no second path to a body here.
    /// </remarks>
    internal void Open(MailboxModel model, WindowReader reader)
    {
        _model = model;
        _reader = reader;
        var view = new ReadingView();
        _view = view;

        // Named after the message, so two open windows are distinguishable in the window list the
        // OS draws. The icon and the opening size come with the title rather than beside it, so a
        // window cannot be given one and not the others.
        Fill(
            view,
            reader.Opened is { Subject.Length: > 0 } opened ? opened.Subject : L10n.MailNoSubject(),
            new SizeInt32(DefaultWidth, DefaultHeight));
        AppearanceApplied(App.Shell?.Painted.Current ?? model.CurrentAppearance);

        view.Init(model, reader, reader.Body is { FromFile: true } ? FileActions() : WindowActions(model, reader));
    }

    /// <summary>The core reader id this window's body arrives in, so the shell can tell whether a
    /// message already has a window.</summary>
    internal string? ReaderId => _reader?.Id;

    /// <summary>Repaints this window when the app's appearance changes under it.</summary>
    internal void AppearanceApplied(Appearance appearance)
    {
        if (Content is FrameworkElement root)
        {
            root.RequestedTheme = MainWindow.Theme(appearance);
        }
    }

    // Reply, reply-all and forward open a COMPOSER WINDOW rather than the shell's inline composer:
    // a draft answering the window in front of you does not belong in a different window behind it.
    // Archive and delete CLOSE this window, because the message has left the folder and there is
    // nothing left for the window to be about; the pane advances to the next message down instead,
    // being a place in a list, but a window is one message.
    private ReadingActions WindowActions(MailboxModel model, WindowReader reader) => new(
        (opened, all) => App.Shell?.ComposeReplyInWindow(opened, all),
        opened => App.Shell?.ComposeForwardInWindow(opened),
        opened =>
        {
            model.Archive(opened.Account, opened.Key);
            Park();
        },
        opened => _ = ReadingActions.DeleteAsync(model, opened, Content?.XamlRoot, remove =>
        {
            remove();
            Park();
            return Task.CompletedTask;
        }),
        // Into this window's own slot. The pane's retry re-opens the pane's message, which from
        // here would leave this window on its error and blank the mailbox behind it.
        () => model.RetryReadingWindow(reader.Id),
        // A composer window of its own, as reply and forward open.
        prefill => App.Shell?.ComposeNewToInWindow(prefill));

    // A message from a file offers none of the mailbox's actions (docs/reading-actions.md): the view
    // hides them, so these are never reached. It has no fetch to retry either, the core having read
    // the file before the window opened. New message, from a person in the header, is a composer
    // window as from any reading window.
    private static ReadingActions FileActions() => new(
        (_, _) => { },
        _ => { },
        _ => { },
        _ => { },
        () => { },
        prefill => App.Shell?.ComposeNewToInWindow(prefill));

    // Both halves of the close: the shell forgets the window, the model forgets the reader and
    // tells the core to drop the body it was holding, and the view releases its browser process.
    // A sanitised body carries every inline image resolved into it, so it is the largest thing
    // either side holds per window.
    protected override void OnParked()
    {
        App.Shell?.ForgetReadingWindow(this);
        if (_reader is { } reader)
        {
            _model?.CloseReadingWindow(reader.Id);
        }
        if (_view is { } view)
        {
            view.Teardown();
            ReleaseProbe.Watch(view, "reading window");
        }
        _model = null;
        _reader = null;
        _view = null;
    }
}
